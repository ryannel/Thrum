// Test-only entry point appended to the production TAAU module.
@group(0) @binding(12) var<storage, read_write> probe_output: array<vec4<f32>, 15>;
@group(0) @binding(13) var<storage, read> probe_cases: array<vec4<f32>, 5>;

@compute @workgroup_size(1)
fn probe_depth(@builtin(global_invocation_id) id: vec3<u32>) {
    let row = probe_cases[id.x];
    let sample = depth_at(vec2(row.y,row.z+f32(id.x*2u)),row.x,textureDimensions(previous_depth));
    let sky = row.w != 0.0;
    let tolerance = max(0.01,row.x*0.01);
    let old_range_control = (sky && sample.y == 0.0)
        || (!sky && sample.x > 0.0 && row.x >= sample.x-tolerance && row.x <= sample.y+tolerance);
    probe_output[id.x*2u] = vec4(sample.xyz,depth_confidence(sample,row.x,sky));
    // An independent quadratic field exposes bilinear history blur. Evaluate
    // the production interpolation weights against its integer-grid samples;
    // the requested analytic value is x*x, while bilinear gives x.
    let x = row.y;
    var quadratic = 0.0;
    for (var k = -1; k <= 2; k++) {
        quadratic += f32(k*k)*history_filter(f32(k)-x);
    }
    probe_output[id.x*2u+1u] = vec4(select(0.0,1.0,old_range_control),quadratic,x*x,x);
    // One bright neighbour under a negative lobe. In cases 0 and 1
    // every source supports all three channels. In 2 an actual zero
    // belongs to the source interval. In 3 and 4 nothing clips.
    let centre=vec3(0.125,0.25,0.5);
    let peaks=array<vec3<f32>,5>(vec3(64.),vec3(8.,0.,0.),vec3(8.,0.,0.),vec3(1.),vec3(0.));
    let spatial=max(vec3(0.),centre+reconstruction_filter(1.5)*peaks[id.x]);
    let minimum=select(centre,vec3(0.,0.25,0.5),id.x==2u);
    probe_output[10u+id.x]=vec4(supported_colour(centre,spatial,minimum),spatial.x);
}
