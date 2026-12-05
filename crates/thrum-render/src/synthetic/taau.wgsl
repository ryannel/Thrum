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
// The private R32 history can spare two mantissa bits for consecutive
// coverage at this draw texel. Keep zero exactly zero (the sky sentinel).
const DEPTH_AGE_MASK: u32 = 3u;
const PERSISTENT_DEPTH_AGE: u32 = 2u; // Three accepted raster phases.
fn unpack_depth(packed: f32) -> f32 {
    if STATIONARY_COVERAGE == 0u { return packed; }
    return bitcast<f32>(bitcast<u32>(packed) & ~DEPTH_AGE_MASK);
}
fn depth_age(packed: f32) -> u32 {
    return bitcast<u32>(packed) & DEPTH_AGE_MASK;
}
fn depth_at(p: vec2<f32>, expected: f32, extent: vec2<u32>) -> vec4<f32> {
    let base = vec2<i32>(floor(p));
    let a = unpack_depth(textureLoad(previous_depth,bounded(base,extent),0).r);
    let b = unpack_depth(textureLoad(previous_depth,bounded(base+vec2(1,0),extent),0).r);
    let c = unpack_depth(textureLoad(previous_depth,bounded(base+vec2(0,1),extent),0).r);
    let d = unpack_depth(textureLoad(previous_depth,bounded(base+vec2(1,1),extent),0).r);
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

// Bits 1..3 of rows 1..3 are the reconstruction footprint. Its guard
// ring lets an end cap see the rest of a thin occluder. Reject only a
// connected three-tap pattern that touches the reconstruction footprint.
fn coherent_loss(rows: array<u32,5>) -> bool {
    for (var y = 1; y <= 3; y++) {
        let a = rows[y-1];
        let b = rows[y];
        let c = rows[y+1];
        let straight = ((b << 1u) & (b >> 1u)) | (a & c)
            | ((a << 1u) & (c >> 1u)) | ((a >> 1u) & (c << 1u));
        if (b & straight & 14u) != 0u { return true; }
    }
    for (var y = 0; y < 4; y++) {
        let a = rows[y];
        let b = rows[y+1];
        let a_right = a >> 1u;
        let b_right = b >> 1u;
        let three = (a & a_right & (b | b_right)) | (b & b_right & (a | a_right));
        let inner = (a & select(14u,0u,y == 0)) | (b & select(14u,0u,y == 3));
        if (three & (inner | (inner >> 1u))) != 0u { return true; }
    }
    return false;
}

fn lost_depth(at: vec2<i32>, extent: vec2<u32>, new_front: f32) -> bool {
    if any(at < vec2(0)) || any(at >= vec2<i32>(extent)) { return false; }
    let packed = textureLoad(previous_depth,at,0).r;
    return depth_age(packed) >= PERSISTENT_DEPTH_AGE && unpack_depth(packed) < new_front;
}

fn lost_line_end(p: vec2<i32>, extent: vec2<u32>, front: f32, rows: array<u32,5>) -> bool {
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            if (rows[y+2] & (1u << u32(x+2))) == 0u { continue; }
            // The ring already checks lines with their centre in the
            // footprint. Follow a connected pair out through each end cap.
            for (var dy = -1; dy <= 1; dy++) {
                for (var dx = -1; dx <= 1; dx++) {
                    let middle = vec2(x+dx,y+dy);
                    if max(abs(middle.x),abs(middle.y)) != 2 { continue; }
                    if (rows[middle.y+2] & (1u << u32(middle.x+2))) != 0u
                        && lost_depth(p+middle+vec2(dx,dy),extent,front) {
                        return true;
                    }
                }
            }
        }
    }
    return false;
}

// A jittered centre can alternate between opaque layers of an unchanged
// footprint. Match the back surface and look for loss of the old
// foreground. A sparse hit can come and go with jitter. Losing coherent
// foreground coverage rejects its history.
fn same_opaque_footprint(p: vec2<i32>, extent: vec2<u32>, current: vec3<f32>) -> bool {
    var taps: array<vec3<f32>,3>;
    var lost: array<u32,5>;
    let new_front = current.x-max(0.01,0.01*current.x);
    var far = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let at = p+vec2(x,y);
            let packed = textureLoad(previous_depth,bounded(at,extent),0).r;
            let z = unpack_depth(packed);
            if z == 0.0 { return false; }
            taps[y+1][x+1] = z;
            let inside = all(at >= vec2(0)) && all(at < vec2<i32>(extent));
            // Adjacent jitter phases can both hit an under-resolved edge.
            // Require broader phase support before declaring its loss.
            let persistent = depth_age(packed) >= PERSISTENT_DEPTH_AGE;
            lost[y+2] |= select(0u,1u << u32(x+2),inside && persistent && z < new_front);
            far = max(far,z);
        }
    }
    let median = median9(taps[0],taps[1],taps[2]);
    let back_matches = abs(current.z-far) <= max(0.01,0.01*current.z);
    let current_tolerance = max(0.01,0.01*current.y);
    let previous_tolerance = max(0.01,0.01*median);
    // A newly sampled foreground is not a disocclusion. It leaves the
    // back surface and the old median in range, even if it now has a majority.
    if !back_matches || current.y > far+current_tolerance
        || median < current.x-previous_tolerance || median > current.z+previous_tolerance {
        return false;
    }
    if (lost[1] | lost[2] | lost[3]) == 0u { return true; }
    if coherent_loss(lost) { return false; }
    for (var y = -2; y <= 2; y++) {
        for (var x = -2; x <= 2; x++) {
            if max(abs(x),abs(y)) != 2 { continue; }
            // Do not turn a single edge texel into a line by repeating it.
            lost[y+2] |= select(0u,1u << u32(x+2),lost_depth(p+vec2(x,y),extent,new_front));
        }
    }
    return !coherent_loss(lost) && !lost_line_end(p,extent,new_front,lost);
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
    var local_luma: array<vec3<f32>,3>;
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
                local_luma[y+1][x+1] = c.x;
                local_depth[y+1][x+1] = z;
            }
        }
    }
    // The jittered raster samples p-jitter. Reconstruct at the output pixel
    // centre, including when disocclusion leaves no usable temporal history.
    // The view-volume shader substitutes this expression before compilation.
    let filtered = max(vec3(0.0),centre+source/source_weight);
    // Keep the checkpoint's mixed sky/geometry ring guard on this selection.
    var edge_filtered = filtered;
    if STATIONARY_COVERAGE != 0u && has_sky_tap && front > 0.0 {
        edge_filtered = clamp(filtered,lower_rgb,upper_rgb);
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
    var weight = nominal_history_weight*support*(1.0-disocclusion);
    // Only depth edges need coverage accumulation. On a continuous receiver
    // the usual colour bounds follow translating lights and shadows instead.
    // An isolated edge may miss the raster this phase, so its existing
    // coverage can survive if the two depth footprints still support it.
    var anchor = 0.0;
    var coverage_blend = 0.0;
    var relit = vec3(0.0);
    var rejected_coverage = false;
    if STATIONARY_COVERAGE != 0u && params.state.y != 0.0 && !has_sky_tap && disocclusion == 0.0 {
        let motion_bound = max(abs(velocity),abs(textureLoad(motion,p,0).xy))/render_per_output;
        // Motion is over the accepted submission interval, not one tick.
        // Keep subpixel coverage through cadence variation and gradually
        // hand it back to reprojection before a contour moves a quarter pixel.
        let stability = 1.0-smoothstep(1.0/8.0,1.0/4.0,max(motion_bound.x,motion_bound.y));
        if stability > 0.0 {
            let retained = textureLoad(history,vec2<i32>(id.xy),0);
            let near = abs((params.previous_view*world_at(nearest,front)).z);
            let far = abs((params.previous_view*world_at(furthest,back)).z);
            var supported = false;
            if params.state.x != 0.0 && retained.a < 0.0 {
                let median_z = median9(local_depth[0],local_depth[1],local_depth[2]);
                let median = abs((params.previous_view*world_at(p,median_z)).z);
                supported = same_opaque_footprint(p,extent,vec3(near,median,far));
                rejected_coverage = !supported;
            }
            if supported || (far-near > max(0.01,0.01*far)
                && curved_depth(local_depth[0],local_depth[1],local_depth[2],front,p,extent)) {
                anchor = max(median9(local_luma[0],local_luma[1],local_luma[2]),0.001*luminance_scale);
            }
            if supported {
                coverage_blend = stability;
                relit = retained.rgb*(anchor/-retained.a);
            }
        }
    }
    if params.state.x == 0.0 || rejected_coverage
        || any(previous < vec2(0.0)) || any(previous > vec2<f32>(output_extent)-vec2(1.0)) {
        weight = 0.0;
    }
    // With usable history, retain the raw jittered sample for the temporal box
    // estimate. Spatial reconstruction supplies pixels without that support;
    // applying it again to converged history broadens the reference footprint.
    let current = mix(bounded_spatial,centre,select(0.0,weight/nominal_history_weight,same_grid));
    var resolved = current;
    if coverage_blend < 1.0 && (STATIONARY_COVERAGE == 0u || weight > 0.0) {
        let rescaled = history_at(previous).rgb*(exposure.values.x/max(previous_exposure.values.x,1e-20));
        let retained_ycocg = ycocg(rescaled);
        let bounded_ycocg = clamp(retained_ycocg,low,high);
        // Preserve the exact value when clipping is unnecessary. A YCoCg round trip
        // and weighted sum can otherwise lose a half-precision ULP on every frame.
        let clipped = select(rgb(bounded_ycocg),rescaled,all(retained_ycocg == bounded_ycocg));
        let a = (1.0-weight)/(1.0+max(0.0,ycocg(current).x/luminance_scale));
        let b = weight/(1.0+max(0.0,ycocg(clipped).x/luminance_scale));
        resolved = max(vec3(0.0),current+(clipped-current)*(b/max(a+b,1e-20)));
    }
    if coverage_blend > 0.0 {
        // A native-sized held view accumulates its jittered raster samples
        // directly, just like the normal same-grid path with valid history.
        let coverage_sample = select(bounded_spatial,centre,same_grid);
        let covered = mix(coverage_sample,relit,nominal_history_weight);
        resolved = max(vec3(0.0),mix(resolved,covered,coverage_blend));
    }
    textureStore(output,vec2<i32>(id.xy),vec4(resolved,1.0));
    let seed = id.x+id.y*output_extent.x+bitcast<u32>(params.jitter.x)*1664525u+bitcast<u32>(params.jitter.y)*1013904223u;
    let retained_colour = vec3(history_round(resolved.r,seed),history_round(resolved.g,seed+374761393u),history_round(resolved.b,seed+668265263u));
    textureStore(next_colour,vec2<i32>(id.xy),vec4(retained_colour,select(exposure.values.x,-anchor,anchor > 0.0)));
    // Each invocation owns one output pixel and, inside the input rectangle,
    // one depth texel. The rest of the retained depth allocation is unreadable.
    if all(id.xy < extent) {
        let raster = vec2<i32>(id.xy);
        let z = textureLoad(depth,raster,0);
        let linear_depth = abs((params.view*world_at(raster,z)).z);
        var stored_depth = select(linear_depth,0.0,z == 0.0);
        if STATIONARY_COVERAGE != 0u && z != 0.0 {
            var age = 0u;
            if params.state.x != 0.0 && params.state.y != 0.0 {
                let old = textureLoad(previous_depth,raster,0).r;
                let old_depth = unpack_depth(old);
                if old_depth > 0.0 && abs(linear_depth-old_depth) <= max(0.01,0.01*linear_depth) {
                    age = min(depth_age(old)+1u,DEPTH_AGE_MASK);
                }
            }
            stored_depth = bitcast<f32>((bitcast<u32>(linear_depth) & ~DEPTH_AGE_MASK) | age);
        }
        textureStore(next_depth,raster,vec4(stored_depth));
    }
}
