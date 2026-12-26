// Test-only entry point appended to the production TAAU module.
@group(0) @binding(14) var<storage, read_write> probe_output: array<vec4<f32>, 25>;
@group(0) @binding(15) var<storage, read> probe_cases: array<vec4<f32>, 5>;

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
    // A newly mixed footprint may have been all sky or all surface.
    // Only the depth tag can contribute. A pair must never become a bit.
    let occupied = id.x % 2u == 0u;
    let colour_tap = vec4(9.,19.,42.,depth_tag(select(0.,2.,occupied)));
    let seed = skyline_seed(colour_tap);
    let mixed = advance_skyline(seed,!occupied,32u);
    if skyline_fraction(mixed) != 0.5 || seed.y != f32(occupied) ||
       is_skyline(skyline_seed(vec4(1.,1.,1.,-1.5)).a) {
        errors++;
    }
    probe_output[15u+id.x]=vec4(skyline_fraction(tap),f32(errors),
        f32(skyline_count(next.a)),f32(skyline_mask(next)));

    // The short mask shares a half-float record with spatial fractions.
    // Send it through both directions of the transition. A reset must
    // immediately forget even a fully occupied previous silhouette.
    let near = f32(id.x) * 0.25;
    var state = advance_skyline(tap,true,1u);
    let first = skyline_estimate(&state,tap,near,0.);
    state = vec4(unpack2x16float(pack2x16float(state.xy)),unpack2x16float(pack2x16float(state.zw)));
    var pair = advance_skyline(state,false,3u);
    let second = skyline_estimate(&pair,state,0.25,2.);
    var growing = pair;
    for (var j=0u;j<7u;j++) {
        let saved = growing;
        growing = advance_skyline(saved,false,32u);
        _ = skyline_estimate(&growing,saved,near,31.);
        growing = vec4(unpack2x16float(pack2x16float(growing.xy)),unpack2x16float(pack2x16float(growing.zw)));
    }
    probe_output[20u+id.x]=vec4(first,second,f32(skyline_mask(growing)),f32(skyline_count(growing.a)));
}
