// Test-only entry point appended to the production TAAU module.
@group(0) @binding(12) var<storage, read_write> probe_output: array<vec4<f32>, 20>;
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
    // Exercise every payload bit on the same normal-half conversion as
    // the history texture. A rolling cycle must forget an earlier solid
    // surface and return the visible fraction regardless of subpixel phase.
    let wanted = array<u32,5>(0u,1u,11u,31u,32u)[id.x];
    var tap = pack_skyline(0xffffffffu,32u);
    var errors = 0u;
    var expected = 0xffffffffu;
    for (var i = 0u; i < 96u; i++) {
        let hit = ((i*13u) & 31u) < wanted;
        tap = advance_skyline(tap,hit,32u);
        tap = vec4(unpack2x16float(pack2x16float(tap.xy)),unpack2x16float(pack2x16float(tap.zw)));
        expected = (expected << 1u) | u32(hit);
        if !is_skyline(tap.a) || is_fine_history(tap.a) || skyline_mask(tap) != expected
            || skyline_count(tap.a) != 32u || matches_depth(tap.a,0.0) {
            errors++;
        }
    }
    let one = advance_skyline(tap,false,1u);
    let next = advance_skyline(one,true,32u);
    probe_output[15u+id.x]=vec4(skyline_fraction(tap),f32(errors),
        f32(skyline_count(next.a)),f32(skyline_mask(next)));
}
