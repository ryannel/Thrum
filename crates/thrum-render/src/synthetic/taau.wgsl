@group(0) @binding(0) var colour: texture_2d<f32>;
@group(0) @binding(1) var depth: texture_depth_2d;
@group(0) @binding(2) var motion: texture_2d<f32>;
@group(0) @binding(3) var reactive: texture_2d<f32>;
@group(0) @binding(4) var history: texture_2d<f32>;
@group(0) @binding(5) var previous_depth: texture_2d<f32>;
@group(0) @binding(6) var output: texture_storage_2d<rgba16float, write>;
@group(0) @binding(7) var next_colour: texture_storage_2d<rgba16float, write>;
@group(0) @binding(8) var next_depth: texture_storage_2d<r32float, write>;
@group(0) @binding(9) var<uniform> params: ReconstructionParams;
@group(0) @binding(10) var<uniform> exposure: ExposureSample;
@group(0) @binding(11) var<uniform> previous_exposure: ExposureSample;

fn ycocg(c: vec3<f32>) -> vec3<f32> {
    return vec3(dot(c,vec3(0.25,0.5,0.25)),(c.r-c.b)*0.5,(-c.r+2.0*c.g-c.b)*0.25);
}
fn rgb(c: vec3<f32>) -> vec3<f32> { return vec3(c.x+c.y-c.z,c.x+c.z,c.x-c.y-c.z); }
fn bounded(p: vec2<i32>, extent: vec2<u32>) -> vec2<i32> {
    return clamp(p,vec2(0),vec2<i32>(extent)-vec2(1));
}
fn reconstruction_filter(distance: f32) -> f32 {
    // Mitchell-Netravali, B = C = 1/3, support two pixels. The source
    // neighbourhood is already loaded for clipping and velocity dilation.
    let x = abs(distance);
    if x < 1.0 { return ((7.0*x-12.0)*x*x+16.0/3.0)/6.0; }
    if x < 2.0 { return (((-7.0/3.0*x+12.0)*x-20.0)*x+32.0/3.0)/6.0; }
    return 0.0;
}
fn history_filter(distance: f32) -> f32 {
    // Interpolating cubic Hermite (Catmull-Rom). Unlike bilinear reprojection,
    // repeated fractional translations retain resolved spatial detail.
    let x = abs(distance);
    if x < 1.0 { return (1.5*x-2.5)*x*x+1.0; }
    if x < 2.0 { return ((-0.5*x+2.5)*x-4.0)*x+2.0; }
    return 0.0;
}
fn history_at(p: vec2<f32>) -> vec4<f32> {
    let base = vec2<i32>(floor(p));
    let f = fract(p);
    let centre = textureLoad(history,bounded(base,textureDimensions(history)),0);
    var difference = vec4(0.0);
    for (var y = -1; y <= 2; y++) {
        let wy = history_filter(f32(y)-f.y);
        for (var x = -1; x <= 2; x++) {
            let weight = history_filter(f32(x)-f.x)*wy;
            difference += (textureLoad(history,bounded(base+vec2(x,y),textureDimensions(history)),0)-centre)*weight;
        }
    }
    // Exact constant preservation also prevents a storage-scale drift. Existing
    // YCoCg neighbourhood clipping bounds the cubic's negative-lobe overshoot.
    return centre+difference;
}
fn depth_at(p: vec2<f32>, expected: f32, extent: vec2<u32>) -> vec4<f32> {
    let base = vec2<i32>(floor(p));
    let a = textureLoad(previous_depth,bounded(base,extent),0).r;
    let b = textureLoad(previous_depth,bounded(base+vec2(1,0),extent),0).r;
    let c = textureLoad(previous_depth,bounded(base+vec2(0,1),extent),0).r;
    let d = textureLoad(previous_depth,bounded(base+vec2(1,1),extent),0).r;
    let depths = vec4(a,b,c,d);
    let f = fract(p);
    let weights = vec4((1.0-f.x)*(1.0-f.y),f.x*(1.0-f.y),(1.0-f.x)*f.y,f.x*f.y);
    let low = min(min(a,b),min(c,d));
    let high = max(max(a,b),max(c,d));
    // Reciprocal view depth is affine on a projected plane. Interpolate it
    // instead of accepting every depth between unrelated foreground/background
    // taps; the latter admits stale occluder colour at a disocclusion.
    let projected = 1.0/max(dot(weights,vec4(1.0)/max(depths,vec4(1e-20))),1e-20);
    let errors = abs(depths-vec4(expected));
    let tolerance = max(0.01,expected*0.01);
    // At a discontinuity, the matching taps support only their share of the
    // footprint. One matching tap must not fully admit mixed colour history.
    let support = dot(weights,select(vec4(0.0),vec4(1.0),errors <= vec4(tolerance)));
    return vec4(low,high,select(projected,0.0,high == 0.0),support);
}
fn depth_confidence(old: vec4<f32>, expected: f32, sky: bool) -> f32 {
    if sky { return select(0.0,1.0,old.y == 0.0); }
    if old.x <= 0.0 { return 0.0; }
    let tolerance = max(0.01,expected*0.01);
    // A projected plane has continuous reciprocal depth even when no corner
    // has the queried depth. Preserve its full temporal support.
    return select(old.w,1.0,abs(expected-old.z) <= tolerance);
}
fn history_round(value: f32, seed: u32) -> f32 {
    // Unbiased quantisation keeps a long temporal average from sticking one
    // half-float ULP away from its mean. Exactly representable values stay exact.
    let bounded_value = clamp(value,0.0,MAX_FINITE_HALF);
    let nearest_bits = pack2x16float(vec2(bounded_value,0.0)) & 65535u;
    let nearest_value = unpack2x16float(nearest_bits).x;
    if nearest_value == bounded_value { return nearest_value; }
    let lower_bits = select(nearest_bits,nearest_bits-1u,nearest_value > bounded_value);
    let lower = unpack2x16float(lower_bits).x;
    let upper = unpack2x16float(lower_bits+1u).x;
    var hash = seed;
    hash = (hash ^ (hash >> 16u))*2246822519u;
    hash = (hash ^ (hash >> 13u))*3266489917u;
    hash = hash ^ (hash >> 16u);
    let random = f32(hash >> 8u)*(1.0/16777216.0);
    return select(lower,upper,random < (bounded_value-lower)/(upper-lower));
}
fn median3(v: vec3<f32>) -> f32 {
    return max(min(v.x,v.y),min(max(v.x,v.y),v.z));
}
fn median9(a: vec3<f32>, b: vec3<f32>, c: vec3<f32>) -> f32 {
    let mins = vec3(min(a.x,min(a.y,a.z)),min(b.x,min(b.y,b.z)),min(c.x,min(c.y,c.z)));
    let maxes = vec3(max(a.x,max(a.y,a.z)),max(b.x,max(b.y,b.z)),max(c.x,max(c.y,c.z)));
    return median3(vec3(max(mins.x,max(mins.y,mins.z)),
        median3(vec3(median3(a),median3(b),median3(c))),min(maxes.x,min(maxes.y,maxes.z))));
}
fn world_at(p: vec2<i32>, depth_value: f32) -> vec4<f32> {
    let uv = (vec2<f32>(p)+vec2(0.5)-params.jitter.xy)/params.state.zw;
    let world_h = params.inverse*vec4(uv*vec2(2.0,-2.0)+vec2(-1.0,1.0),depth_value,1.0);
    return world_h/max(abs(world_h.w),1e-20)*sign(world_h.w);
}

// The selected pass uses the existing colour-history allocation in two modes.
// Positive alpha tags homogeneous colour with the surface's logarithmic
// depth (zero denotes sky). Negative alpha tags coverage, not colour: RG
// contains the two layer depths, B contains their independent luminance
// ratios, and alpha contains the foreground fraction. Invalid mixed taps
// have alpha -3. Never interpolate metadata with the homogeneous colour.
fn depth_tag(z: f32) -> f32 {
    return select(0.0,log2(max(z,1e-9))+32.0,z > 0.0);
}
fn matches_depth(tag: f32, expected: f32) -> bool {
    if tag <= 0.0 || expected <= 0.0 { return tag == 0.0 && expected == 0.0; }
    // Compare in view units, allowing error from the fp16 logarithmic tag.
    return abs(exp2(tag-32.0)-expected) <= max(0.01,0.025*expected);
}
fn coverage_filter(distance: f32, wide: bool) -> f32 {
    let x = abs(distance);
    // A held reduced draw grid needs a flatter response to phase as its
    // samples travel across the footprint. Other edges keep the narrower
    // positive cubic to retain sharp surface boundaries.
    if wide { return 1.0-smoothstep(0.75,2.5,x); }
    if x < 1.0 { return (4.0-6.0*x*x+3.0*x*x*x)/6.0; }
    let tail = max(0.0,2.0-x);
    return tail*tail*tail/6.0;
}
fn mixed_sky_spatial(p: vec2<i32>, extent: vec2<u32>, phase: vec2<f32>,
    local_colour: array<vec3<f32>,9>) -> vec3<f32> {
    let lo = vec2<i32>(floor(phase+0.5))-2;
    var accum = vec4(0.0);
    for (var y = 0; y < 5; y++) {
        for (var x = 0; x < 5; x++) {
            let r = vec2(x,y)+lo;
            let delta = vec2<f32>(r)-phase;
            let w = coverage_filter(delta.x,true)*coverage_filter(delta.y,true);
            if w > 0.0 {
                var sample: vec3<f32>;
                if all(r >= vec2(-1)) && all(r <= vec2(1)) {
                    sample = local_colour[(r.y+1)*3+r.x+1];
                } else { sample = textureLoad(colour,bounded(p+r,extent),0).rgb; }
                accum += w*vec4(sample,1.0);
            }
        }
    }
    return accum.rgb/accum.a;
}
fn history_position(p: vec2<f32>, extent: vec2<u32>) -> bool {
    return all(p >= vec2(0.0)) && all(p <= vec2<f32>(extent)-1.0);
}
// Two seven-bit log-luminance ratios fit in a positive normal fp16 payload
// (bit patterns 0x2000..0x5fff). Decode before gathering. The current anchor
// and per-layer bounds, rather than this ratio, set absolute radiance.
fn pack_ratio(relative: vec2<f32>) -> f32 {
    let code = vec2<u32>(clamp(round(64.0+16.0*log2(max(relative,vec2(0.00001)))),vec2(0.0),vec2(127.0)));
    return unpack2x16float(8192u+code.x+128u*code.y).x;
}
fn unpack_ratio(value: f32) -> vec2<f32> {
    let code = (pack2x16float(vec2(value,0.0)) & 65535u)-8192u;
    return exp2((vec2<f32>(vec2(code & 127u,code >> 7u))-64.0)/16.0);
}
fn layer_history(p: vec2<f32>, expected: vec2<f32>, extent: vec2<u32>) -> vec4<f32> {
    if !history_position(p,extent) { return vec4(0.0); }
    let base = vec2<i32>(floor(p));
    let f = fract(p);
    var amount = vec4(0.0);
    for (var y = 0; y <= 1; y++) {
        for (var x = 0; x <= 1; x++) {
            let at = base+vec2(x,y);
            let tap = textureLoad(history,bounded(at,extent),0);
            if tap.a <= -1.0 && tap.a >= -2.0 && matches_depth(tap.r,expected.x) && matches_depth(tap.g,expected.y) {
                let w = mix(1.0-f.x,f.x,f32(x))*mix(1.0-f.y,f.y,f32(y));
                amount += w*vec4(clamp(-tap.a-1.0,0.0,1.0),1.0,unpack_ratio(tap.b));
            }
        }
    }
    return amount;
}
fn surface_history(p: vec2<f32>, expected: f32, extent: vec2<u32>) -> vec4<f32> {
    let base = vec2<i32>(floor(p));
    let f = fract(p);
    let centre = textureLoad(history,bounded(base,extent),0);
    if all(f == vec2(0.0)) {
        return select(vec4(0.0),vec4(centre.rgb,1.0),matches_depth(centre.a,expected));
    }
    var sum = vec4(0.0);
    var cubic = vec3(0.0);
    var complete = true;
    // Keep the interpolating kernel on an uninterrupted surface. With a
    // missing tap, use only compatible positive-weight contributions; a
    // partial signed kernel is not safe at a reveal.
    for (var y = -1; y <= 2; y++) {
        let wy = history_filter(f32(y)-f.y);
        for (var x = -1; x <= 2; x++) {
            let weight = history_filter(f32(x)-f.x)*wy;
            if weight == 0.0 { continue; }
            let tap = textureLoad(history,bounded(base+vec2(x,y),extent),0);
            if matches_depth(tap.a,expected) {
                cubic += (tap.rgb-centre.rgb)*weight;
                let linear = max(0.0,1.0-abs(f32(x)-f.x))*max(0.0,1.0-abs(f32(y)-f.y));
                sum += linear*vec4(tap.rgb,1.0);
            } else { complete = false; }
        }
    }
    return select(sum,vec4(centre.rgb+cubic,1.0),complete);
}

// Interior columns of flattened four- and five-wide footprints.
const INNER_COLUMNS_4: u32 = 0x00006666u;
const INNER_COLUMNS_5: u32 = 0x00e739ceu;
fn bracketed(front: u32, back: u32, side: u32) -> bool {
    let columns = select(INNER_COLUMNS_4,INNER_COLUMNS_5,side == 5u);
    let horizontal = columns & (back << 1u) & (back >> 1u);
    let vertical = (back << side) & (back >> side);
    let down = side+1u;
    let up = side-1u;
    let diagonal = columns & (((back << down) & (back >> down)) | ((back << up) & (back >> up)));
    return (front & (horizontal | vertical | diagonal)) != 0u;
}

fn curved_depth(a: vec3<f32>, b: vec3<f32>, c: vec3<f32>, front: f32,
    p: vec2<i32>, extent: vec2<u32>) -> bool {
    // Raster depth is affine over a projected plane. A planar slope by
    // itself must not opt a continuous receiver into coverage history.
    let second = vec3(dot(a,vec3(1.0,-2.0,1.0)),dot(b,vec3(1.0,-2.0,1.0)),dot(c,vec3(1.0,-2.0,1.0)));
    let tolerance = 0.005*front;
    let interior_x = p.x > 0 && p.x+1 < i32(extent.x);
    let interior_y = p.y > 0 && p.y+1 < i32(extent.y);
    return (interior_x && any(abs(second) > vec3(tolerance)))
        || (interior_y && any(abs(a-2.0*b+c) > vec3(tolerance)));
}

@compute @workgroup_size(RECONSTRUCTION_WORKGROUP_EDGE, RECONSTRUCTION_WORKGROUP_EDGE)
fn reconstruct(@builtin(global_invocation_id) id: vec3<u32>) {
    let output_extent = textureDimensions(output);
    if any(id.xy >= output_extent) { return; }
    let extent = vec2<u32>(params.state.zw);
    let same_grid = all(extent == output_extent);
    let output_pixel = vec2<f32>(id.xy);
    let render_per_output = vec2<f32>(extent)/vec2<f32>(output_extent);
    let input_pixel = select((output_pixel+0.5)*render_per_output-0.5,output_pixel,same_grid);
    let p = bounded(vec2<i32>(floor(input_pixel+0.5)),extent);
    let phase_offset = input_pixel-vec2<f32>(p);
    var nearest = p;
    var front = textureLoad(depth,p,0);
    var back = front;
    var furthest = p;
    var low = vec3(1e30);
    var high = vec3(-1e30);
    let centre = textureLoad(colour,p,0).rgb;
    var lower_rgb = vec3(1e30);
    var upper_rgb = vec3(-1e30);
    var has_sky_tap = false;
    var local_colour: array<vec3<f32>,9>;
    var local_weights: array<f32,9>;
    var local_depth: array<vec3<f32>,3>;
    var source = vec3(0.0);
    var source_weight = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let at = bounded(p+vec2(x,y),extent);
            let z = textureLoad(depth,at,0);
            if z > front { front = z; nearest = at; }
            let sample = textureLoad(colour,at,0).rgb;
            if STATIONARY_COVERAGE != 0u {
                if z < back { back = z; furthest = at; }
                lower_rgb = min(lower_rgb,sample);
                upper_rgb = max(upper_rgb,sample);
                has_sky_tap = has_sky_tap || z == 0.0;
            }
            let offset = vec2<f32>(f32(x),f32(y))-params.jitter.xy-phase_offset;
            let filter_weight = reconstruction_filter(offset.x)*reconstruction_filter(offset.y);
            source += (sample-centre)*filter_weight;
            source_weight += filter_weight;
            let c = ycocg(sample);
            low = min(low,c); high = max(high,c);
            if STATIONARY_COVERAGE != 0u {
                let index = (y+1)*3+x+1;
                local_colour[index] = sample;
                let d = abs(offset);
                local_weights[index] = max(0.0,1.55-d.x)*max(0.0,1.55-d.y);
                local_depth[y+1][x+1] = z;
            }
        }
    }
    // The jittered raster samples p-jitter. Reconstruct at the output pixel
    // centre, including when disocclusion leaves no usable temporal history.
    // The view-volume shader substitutes this expression before compilation.
    let filtered = max(vec3(0.0),centre+source/source_weight);
    let undersampled = params.state.y != 0.0 && !same_grid;
    // At a held reduced-scale skyline the sky really contributes to the
    // current footprint. Use positive spatial support rather than signed
    // lobes at that boundary, and keep the original local colour bound.
    var edge_filtered = filtered;
    if STATIONARY_COVERAGE != 0u && has_sky_tap && front > 0.0 {
        if undersampled {
            edge_filtered = mixed_sky_spatial(p,extent,params.jitter.xy+phase_offset,local_colour);
        }
        edge_filtered = clamp(edge_filtered,lower_rgb,upper_rgb);
    }
    let velocity = textureLoad(motion,nearest,0).xy;
    let previous = output_pixel+velocity/render_per_output;
    let source_depth = textureLoad(depth,p,0);
    let world = world_at(p,source_depth);
    let expected = abs((params.previous_view*world).z);
    // Colour history is resolved on the output grid. Depth history is a jittered raster
    // on the previous drawn grid. Reproject the source depth sample in its own grid.
    let previous_render = vec2<f32>(p)+velocity-params.jitter.xy;
    let depth_ratio = params.previous_extent.xy/vec2<f32>(extent);
    let depth_pixel = (previous_render+0.5)*depth_ratio-0.5+params.jitter.zw;
    let native_depth_pixel = previous+params.jitter.zw-params.jitter.xy;
    let same_depth_grid = same_grid && all(params.previous_extent.xy == vec2<f32>(extent));
    let old_depth = depth_at(select(depth_pixel,native_depth_pixel,same_depth_grid),expected,vec2<u32>(params.previous_extent.xy));
    let sky = source_depth == 0.0;
    let luminance_scale = max(exposure.values.x*exposure.values.y,1e-20);
    // Negative spatial lobes around an unoccluded solar sample can cancel
    // the sky radiance entirely. Use the original sky sample when a
    // high-contrast highlight drives the interpolant below its support.
    let bounded_spatial = select(edge_filtered, centre,
        sky && high.x > 32.0 * max(low.x, luminance_scale) && ycocg(filtered).x < low.x);
    let support = depth_confidence(old_depth,expected,sky);
    let nominal_history_weight = 0.97;
    let disocclusion = textureLoad(reactive,p,0).r;
    let history_valid = params.state.x != 0.0 && history_position(previous,output_extent);
    var weight = select(0.0,nominal_history_weight*support*(1.0-disocclusion),history_valid);
    var retained = vec4(0.0);
    var resolved = bounded_spatial;

    let opaque_edge = STATIONARY_COVERAGE != 0u && !has_sky_tap
        && curved_depth(local_depth[0],local_depth[1],local_depth[2],
            front*select(1.0,0.10,undersampled),p,extent);
    if opaque_edge {
        // Complete the fractional-phase support, reusing current taps
        // already loaded for clipping. Carry no coverage into a newly
        // exposed footprint without both corresponding layers.
        let widen = params.state.y != 0.0;
        var edge_near = nearest;
        var edge_far = furthest;
        var edge_front = front;
        var edge_back = back;
        var taps: array<vec4<f32>,25>;
        var tap_weights: array<f32,25>;
        var anchor_samples: array<vec3<f32>,3>;
        let phase = params.jitter.xy+phase_offset;
        let native_lo = select(vec2(-1),vec2<i32>(floor(phase))-1,widen);
        let reduced_lo = vec2<i32>(floor(phase+0.5))-2;
        var front_probe = 0u;
        var back_probe = 0u;
        var probe_depth: array<f32,25>;
        if undersampled {
            // Validate that the wider footprint supports an interruption
            // of foreground, not one side of a broad receiving surface.
            let mid = 0.5*(front+back);
            for (var y = 0; y < 5; y++) {
                for (var x = 0; x < 5; x++) {
                    let r = vec2(x,y)+reduced_lo;
                    let i = y*5+x;
                    var z: f32;
                    if all(r >= vec2(-1)) && all(r <= vec2(1)) {
                        z = local_depth[r.y+1][r.x+1];
                    } else {
                        z = textureLoad(depth,bounded(p+r,extent),0);
                    }
                    probe_depth[i] = z;
                    if z == 0.0 { continue; }
                    let bit = 1u << u32(i);
                    front_probe |= select(0u,bit,z > mid);
                    back_probe |= select(0u,bit,z <= mid);
                }
            }
        }
        let wide_filter = undersampled && bracketed(front_probe,back_probe,5u);
        let lo = select(native_lo,reduced_lo,wide_filter);
        let side = select(select(3,4,widen),5,wide_filter);
        var edge_sky = false;
        for (var y = 0; y < side; y++) {
            for (var x = 0; x < side; x++) {
                let r = vec2(x,y)+lo;
                let i = y*side+x;
                let distance = vec2<f32>(r)-phase;
                let w = select(0.0,coverage_filter(distance.x,wide_filter)*coverage_filter(distance.y,wide_filter),widen);
                if all(r >= vec2(-1)) && all(r <= vec2(1)) {
                    let k = (r.y+1)*3+r.x+1;
                    taps[i] = vec4(local_colour[k],local_depth[r.y+1][r.x+1]);
                    tap_weights[i] = select(local_weights[k],w,widen);
                    anchor_samples[r.y+1][r.x+1] = ycocg(local_colour[k]).x;
                } else if w > 0.0 {
                    let at = bounded(p+r,extent);
                    var z: f32;
                    if wide_filter { z = probe_depth[i]; }
                    else { z = textureLoad(depth,at,0); }
                    // This pixel's original footprint is opaque. A sky sample
                    // in the extended support is not either opaque layer.
                    // Mask it rather than switching both layers back to the
                    // signed spatial kernel as the jitter approaches the ridge.
                    if wide_filter && z == 0.0 { continue; }
                    taps[i] = vec4(textureLoad(colour,at,0).rgb,z);
                    tap_weights[i] = w;
                    edge_sky = edge_sky || z == 0.0;
                    if z > edge_front { edge_front = z; edge_near = at; }
                    if z < edge_back { edge_back = z; edge_far = at; }
                }
            }
        }
        let near_world = world_at(edge_near,edge_front);
        let far_world = world_at(edge_far,edge_back);
        let depths = abs(vec2((params.view*near_world).z,(params.view*far_world).z));
        var f = vec4(0.0);
        var b = vec4(0.0);
        let split = 0.5*(edge_front+edge_back);
        var bounds = vec4(1e30,-1e30,1e30,-1e30);
        var front_mask = 0u;
        var back_mask = 0u;
        for (var i = 0; i < side*side; i++) {
            let w = tap_weights[i];
            if w > 0.0 {
                let sample = taps[i].rgb;
                let yy = ycocg(sample).x;
                let tap = w*vec4(sample,1.0);
                if taps[i].a > split {
                    f += tap;
                    front_mask |= 1u << u32(i);
                    bounds.x = min(bounds.x,yy);
                    bounds.y = max(bounds.y,yy);
                } else {
                    b += tap;
                    back_mask |= 1u << u32(i);
                    bounds.z = min(bounds.z,yy);
                    bounds.w = max(bounds.w,yy);
                }
            }
        }
        let current_fraction = f.a/max(f.a+b.a,1e-20);
        // A thin foreground interruption is bracketed by background
        // along an axis or diagonal of the weighted footprint.
        let fine_edge = undersampled && bracketed(front_mask,back_mask,u32(side));
        var fraction = current_fraction;
        var ratio = vec2(1.0);
        if f.a > 0.0 && b.a > 0.0 && !edge_sky {
            let background_velocity = textureLoad(motion,edge_far,0).xy/render_per_output;
            let foreground_velocity = textureLoad(motion,edge_near,0).xy/render_per_output;
            let disagreement = abs(background_velocity-foreground_velocity);
            // A single stored fraction is meaningful only if both layers
            // reproject to the same footprint and share valid visibility.
            let coherence = 1.0-smoothstep(0.125,0.5,max(disagreement.x,disagreement.y));
            let invalid = max(disocclusion,max(textureLoad(reactive,edge_near,0).r,textureLoad(reactive,edge_far,0).r));
            var old = vec4(0.0);
            if history_valid && params.state.y != 0.0 && coherence > 0.0 && invalid < 1.0 {
                let predecessor = abs(vec2((params.previous_view*near_world).z,
                    (params.previous_view*far_world).z));
                old = layer_history(output_pixel+mix(background_velocity,foreground_velocity,current_fraction),
                    predecessor,output_extent);
                let temporal = mix(current_fraction,old.x/max(old.y,1e-20),
                    nominal_history_weight*old.y*coherence*(1.0-invalid));
                // A weak tail cannot give a broad receiver a former layer's
                // coverage. A bracketed thin silhouette still has both
                // layers present, so accumulate the jittered fraction.
                let lo = max(0.5*current_fraction,2.0*current_fraction-1.0);
                let hi = min(2.0*current_fraction,0.5+0.5*current_fraction);
                fraction = select(clamp(temporal,lo,hi),temporal,fine_edge);
            }
            let f_rgb = f.rgb/f.a;
            let b_rgb = b.rgb/b.a;
            let current_y = vec2(ycocg(f_rgb).x,ycocg(b_rgb).x);
            let anchor = max(median9(anchor_samples[0],anchor_samples[1],anchor_samples[2]),0.001*luminance_scale);
            // Coherent illumination changes follow this frame's anchor.
            // Each validated surface clamps its own luminance independently,
            // and chroma comes only from that surface's current taps.
            let bounded_y = clamp(anchor*old.zw/max(old.y,1e-20),bounds.xz,bounds.yw);
            // Min/max alone admits a single luminous tap in the filter
            // tail. Limit history by actual current layer contrast: zero
            // contrast gives a neutral receiver back its current colour.
            let evidence = abs(current_y-vec2(anchor))*select(1.0,3.0,fine_edge);
            let correction = clamp(bounded_y-current_y,-evidence,evidence);
            var y = current_y+correction*(0.95*old.y*coherence*(1.0-invalid));
            if fine_edge {
                // Tone down brief bright hits on subpixel silhouettes, not
                // current chroma or the wider continuous receiving surfaces.
                let excess = max(0.0,y.x-y.y);
                let shoulder = max(anchor*0.55,0.001*luminance_scale);
                y.x -= excess*excess/(excess+shoulder);
            }
            ratio = y/anchor;
            resolved = mix(max(vec3(0.0),b_rgb+vec3(y.y-current_y.y)),
                max(vec3(0.0),f_rgb+vec3(y.x-current_y.x)),fraction);
        } else {
            // A coverage pair without two weighted contributors cannot
            // supply prior radiance for either layer.
            fraction = 2.0;
        }
        retained = vec4(depth_tag(depths.x),depth_tag(depths.y),pack_ratio(ratio),-1.0-fraction);
    } else {
        var rescaled = vec3(0.0);
        let storage_ratio = exposure.values.x/max(previous_exposure.values.x,1e-20);
        if STATIONARY_COVERAGE == 0u {
            rescaled = history_at(previous).rgb*storage_ratio;
        } else if weight > 0.0 {
            let own_motion = textureLoad(motion,p,0).xy/render_per_output;
            let delta = abs(own_motion-velocity/render_per_output);
            let position = output_pixel+own_motion;
            if history_position(position,output_extent) {
                let old = surface_history(position,select(expected,0.0,sky),output_extent);
                rescaled = old.rgb/max(old.a,1e-20)*storage_ratio;
                weight *= old.a*(1.0-smoothstep(0.125,0.5,max(delta.x,delta.y)));
            } else { weight = 0.0; }
        }
        // With usable history, retain the native raster sample for the
        // temporal box estimate. Newly uncovered pixels use the spatial filter.
        let current = mix(bounded_spatial,centre,select(0.0,weight/nominal_history_weight,same_grid));
        let retained_ycocg = ycocg(rescaled);
        let bounded_ycocg = clamp(retained_ycocg,low,high);
        // Rectify luminance and chroma independently. Drop confidence on
        // coherent colour changes outside the current neighbourhood.
        if STATIONARY_COVERAGE != 0u {
            let change = abs(retained_ycocg-bounded_ycocg);
            let deviation = max(change.x,max(change.y,change.z));
            weight *= 1.0-smoothstep(0.0,max(0.001*luminance_scale,0.15*abs(ycocg(current).x)),deviation);
        }
        let clipped = select(rgb(bounded_ycocg),rescaled,all(retained_ycocg == bounded_ycocg));
        let a = (1.0-weight)/(1.0+max(0.0,ycocg(current).x/luminance_scale));
        let b = weight/(1.0+max(0.0,ycocg(clipped).x/luminance_scale));
        resolved = max(vec3(0.0),current+(clipped-current)*(b/max(a+b,1e-20)));
        let seed = id.x+id.y*output_extent.x+bitcast<u32>(params.jitter.x)*1664525u+bitcast<u32>(params.jitter.y)*1013904223u;
        let rounded = vec3(history_round(resolved.r,seed),history_round(resolved.g,seed+374761393u),history_round(resolved.b,seed+668265263u));
        retained = vec4(rounded,select(exposure.values.x,depth_tag(select(abs((params.view*world).z),0.0,sky)),
            STATIONARY_COVERAGE != 0u));
    }
    textureStore(output,vec2<i32>(id.xy),vec4(resolved,1.0));
    textureStore(next_colour,vec2<i32>(id.xy),retained);
    // Each invocation owns one output pixel and, inside the input rectangle,
    // one depth texel. The rest of the retained depth allocation is unreadable.
    if all(id.xy < extent) {
        let raster = vec2<i32>(id.xy);
        let z = textureLoad(depth,raster,0);
        let linear_depth = abs((params.view*world_at(raster,z)).z);
        textureStore(next_depth,raster,vec4(select(linear_depth,0.0,z == 0.0)));
    }
}
