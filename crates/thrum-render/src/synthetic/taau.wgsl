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
@group(0) @binding(12) var between: sampler;
@group(0) @binding(13) var single: sampler;

// Specialized only when the submitted and displayed extents match.
// The generic pipeline handles every scale including a 1:1 grid.
override FULL_SCALE: bool = false;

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
// Do not let a negative Mitchell lobe erase a channel next to a
// bright reflection. Require positive support at every source tap.
// Return the centre colour as a unit to keep the glint's hue.
fn supported_colour(centre:vec3<f32>, spatial:vec3<f32>, lower:vec3<f32>)->vec3<f32> {
    return select(spatial,centre,any((spatial<=vec3(0.)) & (lower>vec3(0.))));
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
    var depths: vec4<f32>;
    if FULL_SCALE && all(extent == textureDimensions(previous_depth)) {
        depths = textureGather(0,previous_depth,single,vec2<f32>(base+1)/vec2<f32>(extent)).wzxy;
    } else {
        depths = vec4(textureLoad(previous_depth,bounded(base,extent),0).r,
            textureLoad(previous_depth,bounded(base+vec2(1,0),extent),0).r,
            textureLoad(previous_depth,bounded(base+vec2(0,1),extent),0).r,
            textureLoad(previous_depth,bounded(base+vec2(1,1),extent),0).r);
    }
    let f = fract(p);
    let weights = vec4((1.0-f.x)*(1.0-f.y),f.x*(1.0-f.y),(1.0-f.x)*f.y,f.x*f.y);
    let low = min(min(depths.x,depths.y),min(depths.z,depths.w));
    let high = max(max(depths.x,depths.y),max(depths.z,depths.w));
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
// The nine depths round a pixel, a row to a column of the matrix. At full scale four reads bring them.
fn depths_around(p: vec2<i32>, extent: vec2<u32>) -> mat3x3<f32> {
    if FULL_SCALE {
        let size = vec2<f32>(extent);
        let at = vec2<f32>(p)/size;
        let next = vec2<f32>(p+1)/size;
        let a = textureGather(depth,single,at);
        let b = textureGather(depth,single,vec2(next.x,at.y));
        let c = textureGather(depth,single,vec2(at.x,next.y));
        let d = textureGather(depth,single,next);
        return mat3x3(vec3(a.wz,b.z),vec3(a.xy,b.y),vec3(c.xy,d.y));
    }
    var found: mat3x3<f32>;
    for (var y = 0; y < 3; y++) {
        for (var x = 0; x < 3; x++) { found[y][x] = textureLoad(depth,bounded(p+vec2(x,y)-1,extent),0); }
    }
    return found;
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
// ratios, and alpha contains the foreground fraction. Fine coverage also
// records consecutive confirmation of both layers. Invalid mixed taps
// have alpha -3. A held skyline uses a separate interval for a raster
// visibility mask. Never interpolate metadata with homogeneous colour.
//
// Use the bits of a positive finite half, rather than storing log(z)
// directly: a constant log step keeps the two depths distinguishable at
// long range. The tag is private to the selected history allocation.
fn depth_tag(z: f32) -> f32 {
    let code = u32(clamp(round(512.0*(log2(max(z,1e-9))+32.0)),0.0,30719.0));
    return select(0.0,unpack2x16float(1024u+code).x,z > 0.0);
}
fn tag_depth(tag: f32) -> f32 {
    let code = (pack2x16float(vec2(tag,0.0)) & 65535u);
    return exp2((f32(code)-1024.0)/512.0-32.0);
}
fn matches_depth(tag: f32, expected: f32) -> bool {
    if tag <= 0.0 || expected <= 0.0 { return tag == 0.0 && expected == 0.0; }
    return abs(tag_depth(tag)-expected) <= max(0.01,0.025*expected);
}
// The tags that `matches_depth` accepts, from the first to the last. A tag grows with the depth it
// stands for, so many taps are held against one depth without working out the depth of each.
fn depth_band(expected: f32) -> vec2<f32> {
    if expected <= 0.0 { return vec2(0.0); }
    let slack = max(0.01,0.025*expected);
    return vec2(depth_tag(max(expected-slack,1e-9)),depth_tag(expected+slack));
}
fn in_band(tag: f32, band: vec2<f32>) -> bool { return tag >= band.x && tag <= band.y; }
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
// Fine coverage uses a disjoint range of finite negative half values.
// Seven payload bits hold coverage, five count accepted predecessors.
const FINE_FIRST: u32 = 0xc800u;
const FINE_LAST: u32 = FINE_FIRST+4095u;
fn fine_bits(alpha: f32) -> u32 {
    return pack2x16float(vec2(alpha,0.0)) & 65535u;
}
fn is_fine_history(alpha: f32) -> bool {
    let code = fine_bits(alpha);
    return code >= FINE_FIRST && code <= FINE_LAST;
}
fn fine_fraction(alpha: f32) -> f32 {
    return f32((fine_bits(alpha)-FINE_FIRST) & 127u)/127.0;
}
fn fine_age(alpha: f32) -> u32 {
    return (fine_bits(alpha)-FINE_FIRST) >> 7u;
}
fn pack_fine(fraction: f32, age: u32) -> f32 {
    return unpack2x16float(FINE_FIRST+128u*age+u32(round(127.0*clamp(fraction,0.0,1.0)))).x;
}
fn shown_fraction(stable: f32, coarse: f32, age: u32) -> f32 {
    // When the raster only occasionally sees a layer, do not emit its
    // instantaneous high-resolution peak. Restore the narrower aperture
    // with repeated phase observations or substantial current area.
    let continuity = smoothstep(12.0,28.0,f32(age));
    let area = smoothstep(0.20,0.42,coarse);
    let supported = min(stable,mix(0.62,1.0,area)*coarse);
    return mix(supported,stable,max(continuity,area));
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
            let fine = is_fine_history(tap.a);
            if (fine || (tap.a <= -1.0 && tap.a >= -2.0))
                && matches_depth(tap.r,expected.x) && matches_depth(tap.g,expected.y) {
                let w = mix(1.0-f.x,f.x,f32(x))*mix(1.0-f.y,f.y,f32(y));
                amount += w*vec4(select(clamp(-tap.a-1.0,0.0,1.0),fine_fraction(tap.a),fine),1.0,unpack_ratio(tap.b));
            }
        }
    }
    return amount;
}
// The tags of the sixteen texels round a place, four to a row of the matrix in no order of note.
fn tags_around(base: vec2<i32>) -> mat4x4<f32> {
    let size = vec2<f32>(textureDimensions(history));
    let low = vec2<f32>(base)/size;
    let high = vec2<f32>(base+2)/size;
    return mat4x4(textureGather(3,history,between,low),textureGather(3,history,between,vec2(high.x,low.y)),
        textureGather(3,history,between,vec2(low.x,high.y)),textureGather(3,history,between,high));
}
// Those sixteen under the weights of `history_filter`, in five reads that each blend up to four of them.
// The corners weigh a two-hundredth at most and are left out. Only for sixteen texels of one surface.
fn cubic_around(base: vec2<i32>, f: vec2<f32>) -> vec3<f32> {
    let before = f*(f*(1.0-0.5*f)-0.5);
    let after = f*f*(0.5*f-0.5);
    let second = f*(f*(2.0-1.5*f)+0.5);
    let inner = 1.0-before-after;
    let size = vec2<f32>(textureDimensions(history));
    let centre = vec2<f32>(base)+0.5;
    let at = (centre+second/inner)/size;
    let low = (centre-1.0)/size;
    let high = (centre+2.0)/size;
    let sides = vec4(before.x*inner.y,after.x*inner.y,inner.x*before.y,inner.x*after.y);
    let middle = inner.x*inner.y;
    let sum = middle*textureSampleLevel(history,between,at,0.0).rgb
        +sides.x*textureSampleLevel(history,between,vec2(low.x,at.y),0.0).rgb
        +sides.y*textureSampleLevel(history,between,vec2(high.x,at.y),0.0).rgb
        +sides.z*textureSampleLevel(history,between,vec2(at.x,low.y),0.0).rgb
        +sides.w*textureSampleLevel(history,between,vec2(at.x,high.y),0.0).rgb;
    return sum/(middle+dot(sides,vec4(1.0)));
}
fn surface_history(p: vec2<f32>, expected: f32, extent: vec2<u32>, whole: bool) -> vec4<f32> {
    let base = vec2<i32>(floor(p));
    let f = fract(p);
    if whole { return vec4(cubic_around(base,f),1.0); }
    let centre = textureLoad(history,bounded(base,extent),0);
    let band = depth_band(expected);
    if all(f == vec2(0.0)) {
        return select(vec4(0.0),vec4(centre.rgb,1.0),in_band(centre.a,band));
    }
    let tags = tags_around(base);
    let lowest = min(min(tags[0],tags[1]),min(tags[2],tags[3]));
    let highest = max(max(tags[0],tags[1]),max(tags[2],tags[3]));
    if all(lowest >= vec4(band.x)) && all(highest <= vec4(band.y)) { return vec4(cubic_around(base,f),1.0); }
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
            if in_band(tap.a,band) {
                cubic += (tap.rgb-centre.rgb)*weight;
                let linear = max(0.0,1.0-abs(f32(x)-f.x))*max(0.0,1.0-abs(f32(y)-f.y));
                sum += linear*vec4(tap.rgb,1.0);
            } else { complete = false; }
        }
    }
    return select(sum,vec4(centre.rgb+cubic,1.0),complete);
}

// The stored luminance that shows as white.
fn white_luminance() -> f32 { return max(exposure.values.x*exposure.values.y,1e-20); }
// `share` of the second colour in the first, as the display will show it. An average of light itself
// lets a tenth of a pixel of sky or lamp fill the whole of it, and the edge is drawn in steps.
fn blend_shown(first: vec3<f32>, second: vec3<f32>, share: f32) -> vec3<f32> {
    let a = (1.0-share)/(1.0+max(0.0,ycocg(first).x/white_luminance()));
    let b = share/(1.0+max(0.0,ycocg(second).x/white_luminance()));
    return max(vec3(0.0),first+(second-first)*(b/max(a+b,1e-20)));
}
fn stored(colour: vec3<f32>, id: vec2<u32>, width: u32) -> vec3<f32> {
    let seed = id.x+id.y*width+bitcast<u32>(params.jitter.x)*1664525u+bitcast<u32>(params.jitter.y)*1013904223u;
    return vec3(history_round(colour.r,seed),history_round(colour.g,seed+374761393u),history_round(colour.b,seed+668265263u));
}
// Whether four texels hold colour of the sky, or of a surface that lies no nearer than this tag says.
fn behind(tags: vec4<f32>, nearest_tag: f32) -> bool {
    return all((tags == vec4(0.0)) | ((tags > vec4(0.0)) & (tags >= vec4(nearest_tag))));
}
// Whether a lamp that may reach this pixel has jumped since the last picture (`jumped` in cluster.rs).
var<private> lamp_jumped: bool = false;
// How far the light at a silhouette has changed since one frame ago, from 0 to 1. Any share of its two
// colours is in reach of the current taps, so a mixture that was right before a lamp came on would stay for
// as long as the history lasts, as a dark line round everything the lamp shines past. The middle one of the
// taps is of the surface that has most of them, and that one also stood by itself in the history, a texel or
// two away. The outermost may be of something thinner, such as the shade in a crease, which the history only
// ever holds mixed. They are asked in the picture in which a lamp jumps. `taps` are the lowest, the highest
// and the middle green.
fn silhouette_change(base: vec2<i32>, taps: vec3<f32>, ratio: f32) -> f32 {
    let size = vec2<f32>(textureDimensions(history));
    let first = vec2<f32>(base)/size;
    let last = vec2<f32>(base+2)/size;
    let green = mat4x4(textureGather(1,history,between,first),textureGather(1,history,between,vec2(last.x,first.y)),
        textureGather(1,history,between,vec2(first.x,last.y)),textureGather(1,history,between,last))*ratio;
    let highest = max(max(green[0],green[1]),max(green[2],green[3]));
    let lowest = min(min(green[0],green[1]),min(green[2],green[3]));
    let bright = max(max(highest.x,highest.y),max(highest.z,highest.w));
    let dark = min(min(lowest.x,lowest.y),min(lowest.z,lowest.w));
    let black = 0.01*white_luminance();
    let now = select(taps.zz,taps.xy,lamp_jumped);
    let change = 1.0-vec2((now.x+black)/(dark+black),(bright+black)/(now.y+black));
    return smoothstep(0.35,0.7,max(change.x,change.y));
}
// What a silhouette showed one frame ago: colour that already holds a share of both surfaces, or of
// either one. Only a tap that stood in front of the nearer surface is refused, as something that has
// moved away. A quarter is slack for ground seen edge on, whose depth runs far within one pixel.
// A held skyline keeps shares instead of colour, which this picture's two colours give back.
fn silhouette_history(p: vec2<f32>, front: f32, extent: vec2<u32>, near: vec3<f32>, far: vec3<f32>,
    taps: vec3<f32>, ratio: f32) -> vec4<f32> {
    let base = vec2<i32>(floor(p));
    let f = fract(p);
    let nearest_tag = depth_tag(0.75*front);
    let tags = tags_around(base);
    if behind(tags[0],nearest_tag) && behind(tags[1],nearest_tag) && behind(tags[2],nearest_tag) && behind(tags[3],nearest_tag) {
        return vec4(max(vec3(0.0),cubic_around(base,f)),1.0)*(1.0-silhouette_change(base,taps,ratio));
    }
    var sum = vec4(0.0);
    var cubic = vec4(0.0);
    var complete = true;
    for (var y = -1; y <= 2; y++) {
        let wy = history_filter(f32(y)-f.y);
        for (var x = -1; x <= 2; x++) {
            var tap = textureLoad(history,bounded(base+vec2(x,y),extent),0);
            if VOLUME_RECONSTRUCTION && is_skyline(tap.a) {
                tap = vec4(blend_shown(far,near,skyline_fraction(tap)),0.0);
            }
            if tap.a == 0.0 || (tap.a > 0.0 && tap.a >= nearest_tag) {
                cubic += vec4(tap.rgb,1.0)*(history_filter(f32(x)-f.x)*wy);
                let linear = max(0.0,1.0-abs(f32(x)-f.x))*max(0.0,1.0-abs(f32(y)-f.y));
                sum += linear*vec4(tap.rgb,1.0);
            } else { complete = false; }
        }
    }
    return select(sum,vec4(max(vec3(0.0),cubic.rgb/cubic.a),1.0),complete);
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

struct CoverageMatch {
    colour: vec3<f32>,
    state: vec4<f32>,
}
// Prior depths suggest where to look, not what to show. Both layers must
// have current weighted taps, even if the inner window missed one. A
// completely unsampled foreground cannot keep its old radiance or coverage.
fn guide_coverage(p: vec2<i32>, extent: vec2<u32>, phase: vec2<f32>,
    output_pixel: vec2<f32>, render_per_output: vec2<f32>, output_extent: vec2<u32>, nearest_motion: vec2<f32>,
    prior: vec4<f32>, anchor: f32, invalid: f32,
    local_colour: array<vec3<f32>,9>, local_depth: mat3x3<f32>) -> CoverageMatch {
    var layers: array<vec4<f32>,2>;
    var broad_mass = vec2(0.0);
    var unmodelled = vec4(0.0);
    var wide_colour: array<vec3<f32>,2>;
    var min_y = vec2(1e30);
    var max_y = vec2(-1e30);
    var errors = vec2(1e30);
    var support: array<vec2<i32>,2>;
    var depths = vec2(0.0);
    let sought = vec2(tag_depth(prior.r),tag_depth(prior.g));
    let exact_tolerance = max(vec2(0.01),0.025*sought);
    // Gather nearby facets of the same thin layer across phases, but
    // keep foreground and background depth windows disjoint.
    let tolerance = max(exact_tolerance,min(0.06*sought,vec2(0.125*(sought.y-sought.x))));

    // A third, nearer layer must not disappear just because it has no
    // retained tag. Test the current centre cell before gathering either
    // historic layer. A fully covering face vetoes even inside the wider
    // facet search band.
    let lower = vec2<i32>(floor(phase));
    let offset = fract(phase);
    var centre_near = 1e30;
    var centre_far = 0.0;
    var covers_with_motion = length(nearest_motion/render_per_output) > 0.0625;
    for (var y = 0; y <= 1; y++) {
        for (var x = 0; x <= 1; x++) {
            let w = mix(1.0-offset.x,offset.x,f32(x))*mix(1.0-offset.y,offset.y,f32(y));
            if w == 0.0 { continue; }
            let r = lower+vec2(x,y);
            let at = bounded(p+r,extent);
            let d = local_depth[r.y+1][r.x+1];
            let z = abs((params.previous_view*world_at(at,d)).z);
            if d > 0.0 && z < sought.x-tolerance.x {
                return CoverageMatch(vec3(0.0),vec4(0.0));
            }
            centre_near = min(centre_near,z);
            centre_far = max(centre_far,select(1e30,z,d > 0.0));
            if covers_with_motion {
                covers_with_motion = d > 0.0 && z < sought.x
                    && length(textureLoad(motion,at,0).xy/render_per_output) > 0.0625;
            }
        }
    }
    // The wider bands below match facets, not visibility. Allow for a
    // full logarithmic tag step (2^(1/512)-1) and the centre's own depth
    // variation before treating a stopped face as a separate layer.
    // During arrival, motion on all covering samples is direct evidence
    // against this stationary pair even if their depths vary.
    let centre_margin = min(exact_tolerance.x,0.00136*sought.x+(centre_far-centre_near));
    if covers_with_motion || centre_far < sought.x-centre_margin {
        return CoverageMatch(vec3(0.0),vec4(0.0));
    }
    let lo = vec2<i32>(floor(phase+0.5))-2;
    for (var y = 0; y < 5; y++) {
        for (var x = 0; x < 5; x++) {
            let r = vec2(x,y)+lo;
            let at = bounded(p+r,extent);
            let near = all(r >= vec2(-1)) && all(r <= vec2(1));
            var raw_depth: f32;
            if near { raw_depth = local_depth[r.y+1][r.x+1]; }
            else { raw_depth = textureLoad(depth,at,0); }
            if raw_depth == 0.0 { continue; }
            let z = abs((params.previous_view*world_at(at,raw_depth)).z);
            let relative = abs(z-sought)/tolerance;
            let layer = select(1u,0u,relative.x < relative.y);
            let delta = vec2<f32>(r)-phase;
            let broad = coverage_filter(delta.x,true)*coverage_filter(delta.y,true);
            if broad <= 0.0 { continue; }
            var rgb_sample: vec3<f32>;
            if near { rgb_sample = local_colour[(r.y+1)*3+r.x+1]; }
            else { rgb_sample = textureLoad(colour,at,0).rgb; }
            if relative[layer] > 1.0 {
                // Coverage history describes only the modelled pair.
                // Other currently visible opaque taps retain their own
                // area and current colour, without becoming either layer.
                unmodelled += broad*vec4(rgb_sample,1.0);
                continue;
            }
            let narrow = max(0.0,history_filter(delta.x))*max(0.0,history_filter(delta.y));
            let w = .82*narrow+.18*broad*(1.0/(3.25*3.25));
            layers[layer] += w*vec4(rgb_sample,1.0);
            broad_mass[layer] += broad;
            wide_colour[layer] += broad*rgb_sample;
            let yy = ycocg(rgb_sample).x;
            min_y[layer] = min(min_y[layer],yy);
            max_y[layer] = max(max_y[layer],yy);
            if relative[layer] < errors[layer] {
                errors[layer] = relative[layer];
                support[layer] = at;
                depths[layer] = z;
            }
        }
    }
    if layers[0].a <= 0.0 || layers[1].a <= 0.0 {
        return CoverageMatch(vec3(0.0),vec4(0.0));
    }
    let vf = textureLoad(motion,support[0],0).xy/render_per_output;
    let vb = textureLoad(motion,support[1],0).xy/render_per_output;
    let held = params.state.y != 0.0;
    // A held camera does not mean zero motion. Reproject very small
    // accepted displacements, but give independently moving edges the
    // ordinary resolve before the wide guide could pull them out of place.
    let outside = select(any(max(abs(vf),abs(vb)) > vec2(0.0625)),
        max(length(vf),length(vb)) > 1.0/128.0,held);
    if outside { return CoverageMatch(vec3(0.0),vec4(0.0)); }
    let reaction = max(invalid,max(textureLoad(reactive,support[0],0).r,textureLoad(reactive,support[1],0).r));
    if reaction >= 1.0 { return CoverageMatch(vec3(0.0),vec4(0.0)); }
    let current = layers[0].a/(layers[0].a+layers[1].a);
    let shift = mix(vb,vf,current);
    var old = vec4(fine_fraction(prior.a),1.0,unpack_ratio(prior.b));
    if any(shift != vec2(0.0)) {
        old = layer_history(output_pixel+shift,sought,output_extent);
    }
    let fraction = mix(current,old.x/max(old.y,1e-20),0.95*old.y*(1.0-reaction));
    let age = select(0u,min(31u,fine_age(prior.a)+1u),old.y >= 0.75);
    let shown = shown_fraction(fraction,broad_mass.x/(broad_mass.x+broad_mass.y),age);
    // Stable coverage alone cannot steady shading when the narrow tap
    // alternates between bright and dark facets. Gather current colour
    // within each validated depth band before clipping the old luminance.
    let fg = mix(layers[0].rgb/layers[0].a,wide_colour[0]/broad_mass.x,0.72);
    let bg = mix(layers[1].rgb/layers[1].a,wide_colour[1]/broad_mass.y,0.55);
    let current_y = vec2(ycocg(fg).x,ycocg(bg).x);
    let bounded_y = clamp(anchor*old.zw/max(old.y,1e-20),min_y,max_y);
    // Contrast inside a layer is also current evidence. Without it, a
    // single tap matching the ambient anchor would reject a legitimate
    // brightness range. A uniform neutral footprint still has zero range.
    let evidence = 3.0*max(abs(current_y-vec2(anchor)),0.5*(max_y-min_y));
    let correction = clamp(bounded_y-current_y,-evidence,evidence)*(.95*old.y*(1.0-reaction));
    let pair_colour = mix(max(vec3(0.0),bg+vec3(correction.y)),max(vec3(0.0),fg+vec3(correction.x)),shown);
    // Normalise over the full current aperture, not only the taps
    // admitting history. A lone bright tap cannot fill a receiver just
    // because most of its actual surface fell outside the two tags.
    let matched = broad_mass.x+broad_mass.y;
    let total_area = matched+unmodelled.a;
    let guided_colour = (matched*pair_colour+unmodelled.rgb)/total_area;
    let spatial_colour = (wide_colour[0]+wide_colour[1]+unmodelled.rgb)/total_area;
    // Narrow area alone can promote a low-contrast return into a flash.
    // Allow it to sharpen a peak only when the two *wide* current colour
    // estimates establish strong contrast. A centred bright dot still
    // has that evidence even when its wide area is small.
    let wide_y = vec2(ycocg(wide_colour[0]).x,ycocg(wide_colour[1]).x)/broad_mass;
    let separation = abs(wide_y.x-wide_y.y)/max(wide_y.x+wide_y.y,1e-20);
    let distinct = smoothstep(0.55,0.8,separation);
    let near_area = max(broad_mass.x,distinct*current*matched)/total_area;
    let lift_weight = mix(0.22,1.0,smoothstep(0.13,0.31,near_area));
    let lifts_spatial = ycocg(guided_colour).x > ycocg(spatial_colour).x;
    let colour_value = mix(spatial_colour,guided_colour,select(1.0,lift_weight,lifts_spatial));
    var current_depths = depths;
    if !held {
        current_depths = abs(vec2((params.view*world_at(support[0],textureLoad(depth,support[0],0))).z,
            (params.view*world_at(support[1],textureLoad(depth,support[1],0))).z));
    }
    return CoverageMatch(colour_value,vec4(depth_tag(current_depths.x),depth_tag(current_depths.y),
        pack_ratio((current_y+correction)/anchor),pack_fine(fraction,age)));
}

fn publish_depth(raster: vec2<i32>, z: f32) {
    let linear_depth = abs((params.view*world_at(raster,z)).z);
    textureStore(next_depth,raster,vec4(select(linear_depth,0.0,z == 0.0)));
}

@compute @workgroup_size(RECONSTRUCTION_WORKGROUP_EDGE, RECONSTRUCTION_WORKGROUP_EDGE)
fn reconstruct(@builtin(global_invocation_id) id: vec3<u32>) {
    let output_extent = textureDimensions(output);
    if any(id.xy >= output_extent) { return; }
    let extent = vec2<u32>(params.state.zw);
    let same_grid = FULL_SCALE || all(extent == output_extent);
    let output_pixel = vec2<f32>(id.xy);
    let along = (output_pixel+0.5)/vec2<f32>(output_extent);
    lamp_jumped = all(along >= params.lamps_jumped.xy) && all(along <= params.lamps_jumped.zw);
    let render_per_output = select(vec2<f32>(extent)/vec2<f32>(output_extent),vec2(1.0),FULL_SCALE);
    let input_pixel = select((output_pixel+0.5)*render_per_output-0.5,output_pixel,same_grid);
    let p = bounded(vec2<i32>(floor(input_pixel+0.5)),extent);
    let phase_offset = input_pixel-vec2<f32>(p);
    var nearest = p;
    let around = depths_around(p,extent);
    let source_depth = around[1][1];
    var front = source_depth;
    var back = front;
    var furthest = p;
    var low = vec3(1e30);
    var high = vec3(-1e30);
    let centre = textureLoad(colour,p,0).rgb;
    var lower_rgb = vec3(1e30);
    var upper_rgb = vec3(-1e30);
    var green: mat3x3<f32>;
    var has_sky_tap = false;
    var local_colour: array<vec3<f32>,9>;
    var local_weights: array<f32,9>;
    var local_y: array<vec3<f32>,3>;
    var source = vec3(0.0);
    var source_weight = 0.0;
    let centred = -params.jitter.xy-phase_offset;
    let across = vec3(reconstruction_filter(centred.x-1.0),reconstruction_filter(centred.x),reconstruction_filter(centred.x+1.0));
    let down = vec3(reconstruction_filter(centred.y-1.0),reconstruction_filter(centred.y),reconstruction_filter(centred.y+1.0));
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let at = bounded(p+vec2(x,y),extent);
            let z = around[y+1][x+1];
            if z > front { front = z; nearest = at; }
            let sample = textureLoad(colour,at,0).rgb;
            lower_rgb = min(lower_rgb,sample);
            if STATIONARY_COVERAGE != 0u {
                if z < back { back = z; furthest = at; }
                upper_rgb = max(upper_rgb,sample);
                green[y+1][x+1] = sample.g;
                has_sky_tap = has_sky_tap || z == 0.0;
            }
            let filter_weight = across[x+1]*down[y+1];
            source += (sample-centre)*filter_weight;
            source_weight += filter_weight;
            let c = ycocg(sample);
            low = min(low,c); high = max(high,c);
            // At full scale the one history of a silhouette does without them.
            if STATIONARY_COVERAGE != 0u && !FULL_SCALE {
                let index = (y+1)*3+x+1;
                local_colour[index] = sample;
                let d = abs(vec2<f32>(f32(x),f32(y))+centred);
                local_weights[index] = max(0.0,1.55-d.x)*max(0.0,1.55-d.y);
                local_y[y+1][x+1] = c.x;
            }
        }
    }
    // Held silhouettes reconstruct visibility first. Current cloud and
    // surface colours never enter one another's temporal history.
    if VOLUME_RECONSTRUCTION && STATIONARY_COVERAGE != 0u && same_grid && params.state.y != 0.0 {
        let z = source_depth;
        let edge = resolve_skyline(p,extent,z > 0.0,has_sky_tap && front > 0.0);
        if edge.state.a < 0.0 {
            textureStore(output,p,vec4(edge.colour,1.0));
            textureStore(next_colour,p,edge.state);
            publish_depth(p,z);
            return;
        }
    }
    // The jittered raster samples p-jitter. Reconstruct at the output pixel
    // centre, including when disocclusion leaves no usable temporal history.
    // A negative Mitchell lobe at the solar limb can remove the entire
    // background. In views with spatial air keep a supported sky sample.
    let spatial = centre+source/source_weight;
    let undershoot = VOLUME_RECONSTRUCTION && source_depth == 0.0 && ycocg(spatial).x < low.x;
    let filtered = max(vec3(0.0),select(spatial,centre,undershoot));
    let velocity = textureLoad(motion,nearest,0).xy;
    let screen = abs(velocity/render_per_output);
    // Continue the reduced-scale aperture through small accepted motion.
    // The pair is still reprojected, and a scale change is not a slow pan.
    let slow = select(1.0-smoothstep(0.0625,0.25,max(screen.x,screen.y)),1.0,params.state.y != 0.0);
    let undersampled = !same_grid && all(vec2<f32>(extent) == params.previous_extent.xy) && slow > 0.0;
    // At a held reduced-scale skyline the sky really contributes to the
    // current footprint. Use positive spatial support rather than signed
    // lobes at that boundary, and keep the original local colour bound.
    var edge_filtered = filtered;
    if STATIONARY_COVERAGE != 0u && has_sky_tap && front > 0.0 {
        if undersampled && !FULL_SCALE {
            edge_filtered = mix(filtered,mixed_sky_spatial(p,extent,params.jitter.xy+phase_offset,local_colour),slow);
        }
        edge_filtered = clamp(edge_filtered,lower_rgb,upper_rgb);
    }
    let previous = output_pixel+velocity/render_per_output;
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
    let luminance_scale = white_luminance();
    // Negative spatial lobes around an unoccluded solar sample can cancel
    // the sky radiance entirely. Use the original sky sample when a
    // high-contrast highlight drives the interpolant below its support.
    let supported = supported_colour(centre,edge_filtered,lower_rgb);
    let bounded_spatial = select(supported, centre,
        sky && high.x > 32.0 * max(low.x, luminance_scale) && ycocg(filtered).x < low.x);
    let support = depth_confidence(old_depth,expected,sky);
    let nominal_history_weight = 0.97;
    let disocclusion = textureLoad(reactive,p,0).r;
    let history_valid = params.state.x != 0.0 && history_position(previous,output_extent);
    var weight = select(0.0,nominal_history_weight*support*(1.0-disocclusion),history_valid);
    var retained = vec4(0.0);
    var resolved = bounded_spatial;

    // In the picture in which a lamp jumps a crease is an edge wherever a tap lies past it. A pixel beside
    // one would else keep the light from before, which the darker surface holds in reach of the taps.
    let opaque_edge = STATIONARY_COVERAGE != 0u && !has_sky_tap
        && curved_depth(around[0],around[1],around[2],
            front*select(select(1.0,0.10,undersampled),0.01,lamp_jumped),p,extent);
    var guided = CoverageMatch(vec3(0.0),vec4(0.0));
    if STATIONARY_COVERAGE != 0u && !FULL_SCALE && undersampled && slow == 1.0 && !has_sky_tap && history_valid && disocclusion < 1.0 {
        let prior = textureLoad(history,vec2<i32>(id.xy),0);
        if is_fine_history(prior.a) && prior.r != prior.g {
            let anchor = max(median9(local_y[0],local_y[1],local_y[2]),0.001*luminance_scale);
            guided = guide_coverage(p,extent,params.jitter.xy+phase_offset,
                output_pixel,render_per_output,output_extent,velocity,prior,anchor,disocclusion,local_colour,around);
        }
    }
    let storage_ratio = exposure.values.x/max(previous_exposure.values.x,1e-20);
    let silhouette = same_grid && front > 0.0 && (has_sky_tap || opaque_edge);
    if silhouette {
        // The pixel holds both surfaces, so its history is the whole mixture, carried with the nearer
        // surface. The jitter shows it one side at a time, and each is in reach of the current taps.
        let near_world = world_at(nearest,front);
        var old = vec4(0.0);
        if history_valid {
            old = silhouette_history(previous,abs((params.previous_view*near_world).z),output_extent,
                textureLoad(colour,nearest,0).rgb,textureLoad(colour,furthest,0).rgb,
                vec3(lower_rgb.g,upper_rgb.g,median9(green[0],green[1],green[2])),storage_ratio);
        }
        let mask = max(disocclusion,textureLoad(reactive,nearest,0).r);
        // Each picture of movement resamples the history, and a long one would blur the edge it holds.
        let keep = mix(nominal_history_weight,0.88,smoothstep(0.0,0.05,length(velocity)));
        weight = keep*old.a*(1.0-mask);
        let clipped = rgb(clamp(ycocg(old.rgb/max(old.a,1e-20)*storage_ratio),low,high));
        resolved = blend_shown(mix(bounded_spatial,centre,weight/keep),clipped,weight);
        retained = vec4(stored(resolved,id.xy,output_extent.x),depth_tag(abs((params.view*near_world).z)));
    } else if guided.state.a < 0.0 {
        resolved = guided.colour;
        retained = guided.state;
    } else if opaque_edge && !FULL_SCALE {
        // Find the two depths and the support of each tap. Retain only
        // the weights across the split. Rereading this small neighbourhood
        // avoids a private array of 25 RGBA taps and 25 probe depths per
        // invocation, even in groups with just one silhouette pixel.
        var edge_near = nearest;
        var edge_far = furthest;
        var edge_front = front;
        var edge_back = back;
        var tap_weights: array<f32,25>;
        let phase = params.jitter.xy+phase_offset;
        let native_lo = select(vec2(-1),vec2<i32>(floor(phase))-1,undersampled);
        let reduced_lo = vec2<i32>(floor(phase+0.5))-2;
        var front_probe = 0u;
        var back_probe = 0u;
        if undersampled {
            // Validate that the wider footprint supports an interruption
            // of foreground, not one side of a broad receiving surface.
            let mid = 0.5*(front+back);
            for (var y = 0; y < 5; y++) {
                for (var x = 0; x < 5; x++) {
                    let r = vec2(x,y)+reduced_lo;
                    let i = y*5+x;
                    let z = textureLoad(depth,bounded(p+r,extent),0);
                    if z == 0.0 { continue; }
                    let bit = 1u << u32(i);
                    front_probe |= select(0u,bit,z > mid);
                    back_probe |= select(0u,bit,z <= mid);
                }
            }
        }
        let wide_filter = undersampled && bracketed(front_probe,back_probe,5u);
        let lo = select(native_lo,reduced_lo,wide_filter);
        let side = select(select(3,4,undersampled),5,wide_filter);
        var edge_sky = false;
        for (var y = 0; y < side; y++) {
            for (var x = 0; x < side; x++) {
                let r = vec2(x,y)+lo;
                let i = y*side+x;
                let distance = vec2<f32>(r)-phase;
                let narrow = coverage_filter(distance.x,false)*coverage_filter(distance.y,false);
                var held_weight = narrow;
                if wide_filter {
                    let broad = coverage_filter(distance.x,true)*coverage_filter(distance.y,true);
                    held_weight = 0.75*narrow+0.25*broad*(1.0/12.0);
                }
                let w = select(0.0,held_weight,undersampled);
                if all(r >= vec2(-1)) && all(r <= vec2(1)) {
                    let k = (r.y+1)*3+r.x+1;
                    tap_weights[i] = mix(local_weights[k],w,select(0.0,slow,undersampled));
                } else if w > 0.0 {
                    let at = bounded(p+r,extent);
                    let z = textureLoad(depth,at,0);
                    // This pixel's original footprint is opaque. A sky sample
                    // in the extended support is not either opaque layer.
                    // Mask it rather than switching both layers back to the
                    // signed spatial kernel as the jitter approaches the ridge.
                    if wide_filter && z == 0.0 { continue; }
                    tap_weights[i] = w*slow;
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
        var broad_mass = vec2(0.0);
        for (var i = 0; i < side*side; i++) {
            let w = tap_weights[i];
            if w > 0.0 {
                let r = vec2(i%side,i/side)+lo;
                let at = bounded(p+r,extent);
                let sample = textureLoad(colour,at,0).rgb;
                let yy = ycocg(sample).x;
                let tap = w*vec4(sample,1.0);
                var broad = w;
                if wide_filter {
                    let delta = vec2<f32>(r)-phase;
                    broad = coverage_filter(delta.x,true)*coverage_filter(delta.y,true);
                }
                if textureLoad(depth,at,0) > split {
                    f += tap;
                    broad_mass.x += broad;
                    front_mask |= 1u << u32(i);
                    bounds.x = min(bounds.x,yy);
                    bounds.y = max(bounds.y,yy);
                } else {
                    b += tap;
                    broad_mass.y += broad;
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
        var age = 0u;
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
            if history_valid && undersampled && coherence > 0.0 && invalid < 1.0 {
                let predecessor = abs(vec2((params.previous_view*near_world).z,
                    (params.previous_view*far_world).z));
                old = layer_history(output_pixel+mix(background_velocity,foreground_velocity,current_fraction),
                    predecessor,output_extent);
                if fine_edge && old.y > 0.95 {
                    let prior = textureLoad(history,vec2<i32>(id.xy),0);
                    if is_fine_history(prior.a) && matches_depth(prior.r,predecessor.x)
                        && matches_depth(prior.g,predecessor.y) {
                        age = min(31u,fine_age(prior.a)+1u);
                    }
                }
                let temporal = mix(current_fraction,old.x/max(old.y,1e-20),
                    nominal_history_weight*old.y*coherence*(1.0-invalid)*slow);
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
            let anchor = max(median9(local_y[0],local_y[1],local_y[2]),0.001*luminance_scale);
            // Coherent illumination changes follow this frame's anchor.
            // Each validated surface clamps its own luminance independently,
            // and chroma comes only from that surface's current taps.
            let bounded_y = clamp(anchor*old.zw/max(old.y,1e-20),bounds.xz,bounds.yw);
            // Min/max alone admits a single luminous tap in the filter
            // tail. Limit history by actual current layer contrast: zero
            // contrast gives a neutral receiver back its current colour.
            let evidence = abs(current_y-vec2(anchor))*select(1.0,3.0,fine_edge);
            let correction = clamp(bounded_y-current_y,-evidence,evidence);
            // Coverage describes how much of a surface is visible, not how bright
            // that surface may be. Keep the validated foreground's radiance even
            // when only a small fraction of a pixel belongs to it.
            let y = current_y+correction*(0.95*old.y*coherence*(1.0-invalid));
            ratio = y/anchor;
            let coarse = broad_mass.x/max(broad_mass.x+broad_mass.y,1e-20);
            let shown = select(fraction,mix(fraction,shown_fraction(fraction,coarse,age),slow),fine_edge);
            resolved = mix(max(vec3(0.0),b_rgb+vec3(y.y-current_y.y)),
                max(vec3(0.0),f_rgb+vec3(y.x-current_y.x)),shown);
        } else {
            // A coverage pair without two weighted contributors cannot
            // supply prior radiance for either layer.
            fraction = 2.0;
        }
        let tag = select(-1.0-fraction,pack_fine(fraction,age),fine_edge && fraction <= 1.0);
        retained = vec4(depth_tag(depths.x),depth_tag(depths.y),pack_ratio(ratio),tag);
    } else {
        var rescaled = vec3(0.0);
        if STATIONARY_COVERAGE == 0u {
            rescaled = history_at(previous).rgb*storage_ratio;
        } else if weight > 0.0 {
            let own_motion = textureLoad(motion,p,0).xy/render_per_output;
            let delta = abs(own_motion-velocity/render_per_output);
            let position = output_pixel+own_motion;
            if history_position(position,output_extent) {
                // Where neither this picture nor the last has an edge, all that the filter reads is one surface.
                let whole = FULL_SCALE && !sky && !has_sky_tap && old_depth.w == 1.0
                    && all(abs(old_depth.xy-expected) <= vec2(max(0.01,0.01*expected)))
                    && abs(1.0/front-1.0/back) <= 0.01/source_depth;
                let old = surface_history(position,select(expected,0.0,sky),output_extent,whole);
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
            // Beside an edge the cubic filter goes past both sides of it by up to a fourteenth of the step.
            // That is no change of the light, and an edge that dropped its history for it came out in stairs.
            let change = max(vec3(0.0),abs(retained_ycocg-bounded_ycocg)-(high-low)/14.0);
            let deviation = max(change.x,max(change.y,change.z));
            // Where the shadow of a lamp that is carried goes by, history that is held to the current taps is at
            // most a pixel behind, and without it the shadow has a ragged rim. A lamp that has just jumped
            // moves no shadow, and what it leaves in the history would stay.
            let least = select(0.8,0.0,lamp_jumped);
            let lost = smoothstep(0.0,max(0.001*luminance_scale,0.15*abs(ycocg(current).x)),deviation);
            weight *= mix(1.0,least,lost);
        }
        let clipped = select(rgb(bounded_ycocg),rescaled,all(retained_ycocg == bounded_ycocg));
        resolved = blend_shown(current,clipped,weight);
        retained = vec4(stored(resolved,id.xy,output_extent.x),select(exposure.values.x,depth_tag(select(abs((params.view*world).z),0.0,sky)),
            STATIONARY_COVERAGE != 0u));
    }
    textureStore(output,vec2<i32>(id.xy),vec4(resolved,1.0));
    textureStore(next_colour,vec2<i32>(id.xy),retained);
    // Each invocation owns one output pixel and, inside the input rectangle,
    // one depth texel. The rest of the retained depth allocation is unreadable.
    if all(id.xy < extent) {
        let raster = vec2<i32>(id.xy);
        publish_depth(raster,textureLoad(depth,raster,0));
    }
}
